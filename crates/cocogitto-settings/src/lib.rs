#![deny(missing_docs)]

//! Configuration and settings for Cocogitto.

use std::collections::HashMap;
use std::fmt;
use std::fmt::Formatter;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use config::{Config, File, FileFormat};
use conventional_commit_parser::commit::CommitType;
use maplit::hashmap;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

mod commit_config;
/// Errors returned while loading settings.
pub mod error;

pub use commit_config::CommitConfig;
pub use error::SettingError;

/// Mapping of Git author signatures to changelog usernames.
pub type AuthorSettings = Vec<AuthorSetting>;

/// Default config file path at the repository root.
pub const DEFAULT_CONFIG_PATH: &str = "cog.toml";
/// Config file location used when there is no `cog.toml` at the repository root.
pub const DOT_CONFIG_PATH: &str = ".config/cog.toml";
static CONFIG_PATH: OnceLock<String> = OnceLock::new();
static DEFAULT_CONFIG_PATH_STRING: Lazy<String> = Lazy::new(|| DEFAULT_CONFIG_PATH.to_owned());

/// # HookType
/// Represents the type of hook that can be executed during version bumping.
///
/// This enum defines the different types of hooks that can be configured
/// to run at specific points during the version bumping process.
#[derive(Copy, Clone)]
pub enum HookType {
    /// Hooks that run before the version bump
    PreBump,
    /// Hooks that run after the version bump
    PostBump,
}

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

/// Override the config file path used by settings loading.
pub fn set_config_path(path: String) {
    CONFIG_PATH
        .set(path)
        .expect("config path should not be set");
}

/// # Settings
/// Configuration structure for the Cocogitto tool.
///
/// This struct defines the main configuration options for Cocogitto, including settings
/// for version generation, changelog handling, commit conventions, hooks, and monorepo support.
///
///  **Example :**
/// ```toml
/// # Basic settings
/// from_latest_tag = true
/// ignore_merge_commits = true
///
/// # Changelog settings
/// [changelog]
/// path = "CHANGELOG.md"
/// template = "remote"
///
/// # Git hooks
/// [git_hooks.pre-commit]
/// script = "./scripts/pre-commit.sh"
///
/// # Monorepo configuration
/// [packages.my-package]
/// path = "packages/my-package"
/// ```
/// # MonorepoConfig
/// Configuration for monorepo support including packages and dependency resolver.
///
/// This struct defines the monorepo configuration including all packages
/// and a single dependency resolver to use for determining package bump order.
///
///  **Example :**
/// ```toml
/// [monorepo]
/// resolver = "Cargo"
///
/// [monorepo.packages.my-package]
/// path = "packages/my-package"
/// ```
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Eq, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct MonorepoConfig {
    /// Dependency resolver to use for determining package bump order.
    pub resolver: Option<String>,
    /// Monorepo packages configuration.
    pub packages: HashMap<String, MonoRepoPackage>,
}

#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, default)]
/// # Settings
/// Configuration structure for the Cocogitto tool.
///
/// This struct defines the main configuration options for Cocogitto, including settings
/// for version generation, changelog handling, commit conventions, hooks, and monorepo support.
///
///  **Example :**
/// ```toml
/// # Basic settings
/// from_latest_tag = true
/// ignore_merge_commits = true
///
/// # Changelog settings
/// [changelog]
/// path = "CHANGELOG.md"
/// template = "remote"
///
/// # Git hooks
/// [git_hooks.pre-commit]
/// script = "./scripts/pre-commit.sh"
///
/// # Monorepo configuration
/// [packages.my-package]
/// path = "packages/my-package"
/// ```
pub struct Settings {
    /// Whether to only consider commits since the latest SemVer tag.
    pub from_latest_tag: bool,
    /// A list of glob patterns to allow bumping only on matching branches.
    pub ignore_merge_commits: bool,
    /// Silently ignore fixup commits
    pub ignore_fixup_commits: bool,
    /// Whether to generate a changelog or not during bump.
    pub disable_changelog: bool,
    /// Whether to create a bump commit or not.
    pub disable_bump_commit: bool,
    /// Activate or deactivate global tag generation for mono-repository.
    pub generate_mono_repository_global_tag: bool,
    /// Activate or deactivate package tag generation for mono-repository.
    pub generate_mono_repository_package_tags: bool,
    /// Specify the version separator character for mono-repository package's tags.
    pub monorepo_version_separator: Option<String>,
    /// A list of glob patterns to allow bumping only on matching branches.
    pub branch_whitelist: Vec<String>,
    /// Set a tag prefix value for cocogitto. For instance if you have a `v`
    /// as a tag prefix, cocogitto will generate versions starting with `v` and
    /// commands like `cog changelog` will pick only those versions.
    pub tag_prefix: Option<String>,
    /// Default pre-release pattern to be used when auto-incrementing pre-release versions.
    /// It must contain exactly one wildcard `*` to be replaced by the numeric identifier.
    pub pre: String,
    /// A "skip-ci" string to add to the commits when using the `bump` or `commit` commands.
    /// Default value is `[skip ci].
    pub skip_ci: String,
    /// Allows to perform bump even if there are untracked or uncommitted changes.
    pub skip_untracked: bool,
    /// Hooks that will be executed before a bump command in root dir.
    pub pre_bump_hooks: Vec<String>,
    /// Hooks that will be executed after a bump command in root dir.
    pub post_bump_hooks: Vec<String>,
    /// Hooks that will be executed before a bump command in package dir.
    pub pre_package_bump_hooks: Vec<String>,
    /// Hooks that will be executed after a bump command in package dir.
    pub post_package_bump_hooks: Vec<String>,
    /// Git hooks configuration.
    pub git_hooks: HashMap<GitHookType, GitHook>,
    /// Custom commit types configuration.
    // Note: the custom serde deserializer is needed to be able to serialize from an empty object `{}`
    // to disable default commit. This translates to `Option<CommitConfig>` in the schemar doc generator.
    pub commit_types: HashMap<String, CommitConfig>,
    /// Changelog configuration.
    pub changelog: Changelog,
    /// Custom bump profiles configurations.
    pub bump_profiles: HashMap<String, BumpProfile>,
    /// Monorepo configuration.
    pub monorepo: Option<MonorepoConfig>,
    /// List of valid commit scopes.
    pub scopes: Option<Vec<String>>,
    /// Reject commits whose summary line (the first line) ends with whitespace.
    pub disallow_trailing_whitespace: bool,
    /// Require the commit description to start with a `lowercase` or an `uppercase` letter.
    /// Descriptions starting with a non-letter character are always accepted.
    /// When unset, any case is accepted.
    pub description_case: Option<DescriptionCase>,
}

/// # DescriptionCase
/// The case the first letter of a commit description must have.
///
///  **Example :**
/// ```toml
/// description_case = "lowercase"
/// ```
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Serialize, Eq, PartialEq, Copy, Clone)]
#[serde(rename_all = "lowercase")]
pub enum DescriptionCase {
    /// The description must start with a lowercase letter, e.g. `feat: add login`.
    Lowercase,
    /// The description must start with an uppercase letter, e.g. `feat: Add login`.
    Uppercase,
}

impl<'de> Deserialize<'de> for DescriptionCase {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        match value.to_lowercase().as_str() {
            "lowercase" => Ok(DescriptionCase::Lowercase),
            "uppercase" => Ok(DescriptionCase::Uppercase),
            _ => Err(serde::de::Error::custom(format!(
                "invalid `description_case` value `{value}`, expected `lowercase` or `uppercase`"
            ))),
        }
    }
}

impl DescriptionCase {
    /// Whether `description` starts with a letter of this case, or with a non-letter character.
    pub fn matches(self, description: &str) -> bool {
        match description.chars().next() {
            Some(first) => match self {
                DescriptionCase::Lowercase => !first.is_uppercase(),
                DescriptionCase::Uppercase => !first.is_lowercase(),
            },
            None => true,
        }
    }

    /// Change the case of the first letter of `description` to this case.
    pub fn apply(self, description: &str) -> String {
        let mut chars = description.chars();
        match chars.next() {
            Some(first) => {
                let first: String = match self {
                    DescriptionCase::Lowercase => first.to_lowercase().collect(),
                    DescriptionCase::Uppercase => first.to_uppercase().collect(),
                };
                first + chars.as_str()
            }
            None => String::new(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            from_latest_tag: false,
            ignore_merge_commits: false,
            ignore_fixup_commits: false,
            disable_changelog: false,
            disable_bump_commit: false,
            generate_mono_repository_global_tag: true,
            generate_mono_repository_package_tags: true,
            monorepo_version_separator: None,
            branch_whitelist: vec![],
            tag_prefix: None,
            pre: "alpha.*".to_string(),
            skip_ci: "[skip ci]".to_string(),
            skip_untracked: false,
            pre_bump_hooks: vec![],
            post_bump_hooks: vec![],
            pre_package_bump_hooks: vec![],
            post_package_bump_hooks: vec![],
            git_hooks: HashMap::new(),
            commit_types: Default::default(),
            changelog: Default::default(),
            bump_profiles: Default::default(),
            monorepo: Default::default(),
            scopes: Default::default(),
            disallow_trailing_whitespace: false,
            description_case: None,
        }
    }
}

/// # GitHookType
/// Represents the different types of Git hooks that can be configured.
///
/// This enum defines all the standard Git hook types that can be used
/// in the configuration. Each variant corresponds to a specific Git hook
/// that gets triggered at different points in Git's execution.
///
///  **Example :**
/// ```toml
/// [git_hooks.pre-commit]
/// script = "./scripts/pre-commit.sh"
/// ```
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Eq, PartialEq, Hash, Copy, Clone)]
#[serde(deny_unknown_fields, rename_all = "kebab-case", into = "&str")]
pub enum GitHookType {
    /// Hook that is invoked by `git-am`.
    ApplypatchMsg,
    /// Hook that is invoked by `git-am`.
    PreApplypatch,
    /// Hook that is invoked by `git-am`.
    PostApplypatch,
    /// Hook that is invoked by `git-commit`.
    PreCommit,
    /// Hook that is invoked by `git-merge`.
    PreMergeCommit,
    /// Hook that is invoked by `git-commit`.
    PrePrepareCommitMsg,
    /// Hook that is invoked by `git-commit`.
    CommitMsg,
    /// Hook that is invoked by `git-commit`.
    PostCommit,
    /// Hook that is invoked by `git-rebase`.
    PreRebase,
    /// Hook that is invoked by `git-checkout`.
    PostCheckout,
    /// Hook that is invoked by `git-merge`.
    PostMerge,
    /// Hook that is invoked by `git-push`.
    PrePush,
    /// Hook that is invoked by `git-gc`.
    PreAutoGc,
    /// Hook that is invoked by commands that rewrite commits.
    PostRewrite,
    /// Hook that is invoked by `git-send-email`.
    SendemailValidate,
    /// Hook that is invoked by `git-fsmonitor--daemon`.
    FsmonitorWatchman,
    /// Hook that is invoked by `git-p4`.
    P4Changelist,
    /// Hook that is invoked by `git-p4`.
    P4PrepareChangelist,
    /// Hook that is invoked by `git-p4`.
    P4Postchangelist,
    /// Hook that is invoked by `git-p4`.
    P4PreSubmit,
    /// Hook that is invoked by `git-update-index`.
    PostIndexChange,
}

impl From<String> for GitHookType {
    fn from(value: String) -> Self {
        match value.as_str() {
            "applypatch-msg" => Self::ApplypatchMsg,
            "pre-applypatch" => Self::PreApplypatch,
            "post-applypatch" => Self::PostApplypatch,
            "pre-commit" => Self::PreCommit,
            "pre-merge-commit" => Self::PreMergeCommit,
            "pre-commit-msg" => Self::PrePrepareCommitMsg,
            "commit-msg" => Self::CommitMsg,
            "post-commit" => Self::PostCommit,
            "pre-rebase" => Self::PreRebase,
            "post-checkout" => Self::PostCheckout,
            "post-merge" => Self::PostMerge,
            "pre-push" => Self::PrePush,
            "pre-auto-gc" => Self::PreAutoGc,
            "post-rewrite" => Self::PostRewrite,
            "sendemail-validate" => Self::SendemailValidate,
            "fsmonitor-watchman" => Self::FsmonitorWatchman,
            "p4-changelist" => Self::P4Changelist,
            "p4-prepare-changelist" => Self::P4PrepareChangelist,
            "p4-postchangelist" => Self::P4Postchangelist,
            "p4-pre-submit" => Self::P4PreSubmit,
            "post-index-change" => Self::PostIndexChange,
            _ => unreachable!(),
        }
    }
}

impl From<GitHookType> for &str {
    fn from(val: GitHookType) -> Self {
        match val {
            GitHookType::ApplypatchMsg => "applypatch-msg",
            GitHookType::PreApplypatch => "pre-applypatch",
            GitHookType::PostApplypatch => "post-applypatch",
            GitHookType::PreCommit => "pre-commit",
            GitHookType::PreMergeCommit => "pre-merge-commit",
            GitHookType::PrePrepareCommitMsg => "pre-commit-msg",
            GitHookType::CommitMsg => "commit-msg",
            GitHookType::PostCommit => "post-commit",
            GitHookType::PreRebase => "pre-rebase",
            GitHookType::PostCheckout => "post-checkout",
            GitHookType::PostMerge => "post-merge",
            GitHookType::PrePush => "pre-push",
            GitHookType::PreAutoGc => "pre-auto-gc",
            GitHookType::PostRewrite => "post-rewrite",
            GitHookType::SendemailValidate => "sendemail-validate",
            GitHookType::FsmonitorWatchman => "fsmonitor-watchman",
            GitHookType::P4Changelist => "p4-changelist",
            GitHookType::P4PrepareChangelist => "p4-prepare-changelist",
            GitHookType::P4Postchangelist => "p4-postchangelist",
            GitHookType::P4PreSubmit => "p4-pre-submit",
            GitHookType::PostIndexChange => "post-index-change",
        }
    }
}

impl fmt::Display for GitHookType {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let value: &str = (*self).into();
        write!(f, "{value}")
    }
}

/// # GitHook
/// A GitHook can be defined either as a script string that will be executed directly,
/// or as a path to a script file that will be executed
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, untagged)]
pub enum GitHook {
    /// Direct script string that will be executed
    Script {
        /// The script content to execute
        script: String,
    },
    /// Path to a script file that will be executed
    File {
        /// The path to the script file
        path: PathBuf,
    },
}

/// # MonoRepoPackage
/// Configuration for a package in a monorepo setup.
///
/// This struct defines how a single package within a monorepo should be handled,
/// including its location, included/excluded files, changelog settings, and bump behavior.
///
///  **Example :**
/// ```toml
/// [packages.my-package]
/// path = "packages/my-package"
/// include = ["packages/my-package/**"]
/// ignore = ["**/test/**"]
/// changelog_path = "CHANGELOG.md"
/// public_api = true
/// bump_order = 1
/// ```
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct MonoRepoPackage {
    /// The package path, relative to the repository root dir.
    /// Used to scan commits and set hook commands current directory.
    pub path: PathBuf,
    /// List of globs for additional paths to include, relative to
    /// the repository root dir.
    pub include: Vec<String>,
    /// List of globs for paths to ignore, relative to
    /// the repository root dir.
    pub ignore: Vec<String>,
    /// Where to write the changelog.
    pub changelog_path: Option<String>,
    /// Bumping package marked as public api will increment
    /// the global monorepo version when using `cog bump --auto`.
    pub public_api: bool,
    /// Ordering of packages in the changelog, this affect in which order
    /// packages will be bumped.
    pub bump_order: Option<usize>,
    /// Overrides `pre_package_bump_hooks`.
    pub pre_bump_hooks: Option<Vec<String>>,
    /// Overrides `post_package_bump_hooks`.
    pub post_bump_hooks: Option<Vec<String>>,
    /// Custom profile to override `pre_bump_hooks`, `post_bump_hooks`.
    pub bump_profiles: HashMap<String, BumpProfile>,
}

impl Default for &MonoRepoPackage {
    fn default() -> Self {
        let package = Box::new(MonoRepoPackage {
            path: Default::default(),
            include: vec![],
            ignore: vec![],
            changelog_path: None,
            pre_bump_hooks: None,
            post_bump_hooks: None,
            bump_profiles: Default::default(),
            public_api: true,
            bump_order: None,
        });

        Box::leak(package)
    }
}

impl Default for MonoRepoPackage {
    fn default() -> Self {
        Self {
            path: Default::default(),
            include: vec![],
            ignore: vec![],
            changelog_path: None,
            pre_bump_hooks: None,
            post_bump_hooks: None,
            bump_profiles: Default::default(),
            public_api: true,
            bump_order: None,
        }
    }
}

impl MonoRepoPackage {
    /// Returns the path to the changelog file for this package.
    ///
    /// If a custom changelog path is configured, it returns that path.
    /// Otherwise, it returns the default path: `<package_path>/CHANGELOG.md`.
    pub fn changelog_path(&self) -> PathBuf {
        self.changelog_path
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| self.path.join("CHANGELOG.md"))
    }
}

/// # Changelog
/// Configuration for changelog generation.
///
/// This struct defines how the changelog should be generated,
/// including templates, remote repository information, and author settings.
///
///  **Example :**
/// ```toml
/// [changelog]
/// template = "remote"
/// path = "CHANGELOG.md"
/// remote = "github.com"
/// owner = "cocogitto"
/// repository = "cocogitto"
/// ```
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Clone, Eq, PartialEq)]
#[serde(deny_unknown_fields, default)]
pub struct Changelog {
    /// Template to use for changelog generation. Can be "remote", "full_hash" or a custom template path
    pub template: Option<String>,
    /// Template to use for package changelogs in monorepos
    pub package_template: Option<String>,
    /// Remote Git repository URL (e.g. "github.com")
    pub remote: Option<String>,
    /// Path where changelog file should be written
    pub path: PathBuf,
    /// Repository owner/organization name
    pub owner: Option<String>,
    /// Repository name
    pub repository: Option<String>,
    /// Text to write for the first release in place of its commits, e.g. "Initial release."
    pub first_release: Option<String>,
    /// Author mappings for changelog generation
    pub authors: AuthorSettings,
}

impl Default for Changelog {
    fn default() -> Self {
        Changelog {
            template: None,
            package_template: None,
            remote: None,
            path: PathBuf::from("CHANGELOG.md"),
            owner: None,
            repository: None,
            first_release: None,
            authors: vec![],
        }
    }
}

/// # AuthorSetting
/// Configuration for mapping Git signatures to usernames.
///
/// This struct defines the mapping between a Git commit signature (email address)
/// and the corresponding username to use in changelog generation.
///
///  **Example :**
/// ```toml
/// [[changelog.authors]]
/// signature = "user@example.com"
/// username = "githubuser"
/// ```
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Clone, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AuthorSetting {
    /// The Git commit signature (typically an email address)
    pub signature: String,
    /// The username to display in changelogs
    pub username: String,
}

/// # BumpProfile
/// A custom profile for configuring hooks that run before and after version bumps.
///
/// Bump profiles allow defining different sets of hooks that can be selected
/// when running bump commands.
///
///  **Example :**
/// ```toml
/// [bump_profiles.production]
/// pre_bump_hooks = ["./scripts/pre-release.sh"]
/// post_bump_hooks = ["./scripts/post-release.sh"]
/// ```
#[cfg_attr(feature = "docgen", derive(cog_schemars::JsonSchema))]
#[derive(Debug, Deserialize, Serialize, Default, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BumpProfile {
    /// List of hooks to run before bumping the version
    #[serde(default)]
    pub pre_bump_hooks: Vec<String>,
    /// List of hooks to run after bumping the version
    #[serde(default)]
    pub post_bump_hooks: Vec<String>,
}

impl Settings {
    /// Load settings from anything convertible into `Settings`, such as a repository or path.
    // Fails only if config exists and is malformed
    pub fn get<T: TryInto<Settings, Error = SettingError>>(
        repository: T,
    ) -> Result<Self, SettingError> {
        repository.try_into()
    }

    /// Returns the configured monorepo packages, or an empty map when not a monorepo.
    pub fn list_packages(&self) -> &HashMap<String, MonoRepoPackage> {
        static EMPTY_PACKAGES: Lazy<HashMap<String, MonoRepoPackage>> = Lazy::new(HashMap::new);
        self.monorepo
            .as_ref()
            .map(|mr| &mr.packages)
            .unwrap_or(&EMPTY_PACKAGES)
    }

    /// Loads and merges commit types configuration.
    ///
    /// This method combines default commit types with any custom configurations
    /// defined in the settings, applying overrides where specified.
    ///
    /// # Returns
    ///
    /// * `HashMap<CommitType, CommitConfig>` - A map of commit types to their configurations
    pub fn load_commit_types(&self) -> HashMap<CommitType, CommitConfig> {
        let commit_settings = self.commit_types.clone();
        let mut custom_types = HashMap::new();

        commit_settings.iter().for_each(|(key, value)| {
            let _ = custom_types.insert(CommitType::from(key.as_str()), value.clone());
        });

        let mut default_types: HashMap<CommitType, CommitConfig> =
            Settings::default_commit_config()
                .into_iter()
                .map(|(key, config)| {
                    if let Some(custom_config) = custom_types.remove(&key) {
                        let config = config.merge(custom_config);
                        (key, config)
                    } else {
                        (key, config)
                    }
                })
                .collect();

        default_types.extend(custom_types);
        default_types
            .into_iter()
            .filter(|(_, config)| !config.none())
            .collect()
    }

    /// Returns the configured commit scopes, if any.
    ///
    /// # Returns
    ///
    /// * `Option<Vec<String>>` - List of valid commit scopes, or None if not configured
    pub fn commit_scopes(&self) -> Option<Vec<String>> {
        self.scopes.clone()
    }

    fn default_commit_config() -> HashMap<CommitType, CommitConfig> {
        hashmap! {
            CommitType::Feature => CommitConfig::new("Features").with_minor_bump().with_order(1),
            CommitType::BugFix => CommitConfig::new("Bug Fixes").with_patch_bump().with_order(2),
            CommitType::Performances => CommitConfig::new("Performance Improvements").with_order(3),
            CommitType::Revert => CommitConfig::new("Revert").with_order(4),
            CommitType::Documentation => CommitConfig::new("Documentation").with_order(5),
            CommitType::Test => CommitConfig::new("Tests").with_order(6),
            CommitType::Build => CommitConfig::new("Build system").with_order(7),
            CommitType::Ci => CommitConfig::new("Continuous Integration").with_order(8),
            CommitType::Refactor => CommitConfig::new("Refactoring").with_order(9),
            CommitType::Chore => CommitConfig::new("Miscellaneous Chores").with_order(10),
            CommitType::Style => CommitConfig::new("Style").with_order(11),
        }
    }

    /// Returns the version separator for monorepo package tags.
    ///
    /// # Returns
    ///
    /// * `Option<&str>` - The separator string, or None if monorepo is not configured
    pub fn monorepo_separator(&self) -> Option<&str> {
        if self
            .monorepo
            .as_ref()
            .map(|m| m.packages.is_empty())
            .unwrap_or(true)
        {
            None
        } else {
            self.monorepo_version_separator.as_deref().or(Some("-"))
        }
    }

    /// Returns an iterator over all package paths in the monorepo.
    ///
    /// # Returns
    ///
    /// * `impl Iterator<Item = &Path>` - Iterator over package paths
    pub fn package_paths(&self) -> impl Iterator<Item = &Path> {
        self.monorepo
            .as_ref()
            .map(|m| m.packages.values())
            .unwrap_or_default()
            .map(|package| package.path.as_path())
    }

    /// Looks up the username for a given Git commit author signature.
    pub fn commit_username(&self, author: &str) -> Option<&str> {
        self.changelog
            .authors
            .iter()
            .find(|author_map| author_map.signature == author)
            .map(|author| author.username.as_str())
    }

    /// Returns the configured path to the changelog file.
    pub fn changelog_path(&self) -> &PathBuf {
        &self.changelog.path
    }
}

impl TryFrom<String> for Settings {
    type Error = SettingError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty() {
            Ok(Settings::default())
        } else {
            Config::builder()
                .add_source(File::from_str(&value, FileFormat::Toml))
                .build()
                .map_err(SettingError::from)?
                .try_deserialize()
                .map_err(SettingError::from)
        }
    }
}

impl TryFrom<&Path> for Settings {
    type Error = SettingError;

    fn try_from(repo_path: &Path) -> Result<Self, Self::Error> {
        let config_path = resolve_config_path(repo_path);
        let settings_path = repo_path.join(&config_path);
        if settings_path.exists() {
            Config::builder()
                .add_source(File::from(settings_path))
                .build()
                .and_then(Config::try_deserialize)
                .map_err(|err| SettingError::in_file(&config_path, err))
        } else {
            Ok(Settings::default())
        }
    }
}

#[cfg(test)]
mod test {
    use std::fs;
    use std::path::Path;

    use conventional_commit_parser::commit::CommitType;
    use sealed_test::prelude::*;
    use speculoos::prelude::*;

    use super::{resolve_config_path, DescriptionCase, Settings};
    use crate::{DEFAULT_CONFIG_PATH, DOT_CONFIG_PATH};

    #[test]
    fn should_disable_default_commit_type() -> anyhow::Result<()> {
        let settings = r#"
[commit_types]
feat = {}
"#;

        let settings = Settings::try_from(settings.to_string())?;
        let commit_types = settings.load_commit_types();

        assert_that!(commit_types.keys()).does_not_contain(&CommitType::Feature);
        assert_that!(commit_types.keys()).contains(&CommitType::BugFix);
        Ok(())
    }

    #[test]
    fn description_case_matches_first_letter() {
        // Arrange
        let cases = [
            (DescriptionCase::Lowercase, "add login", true),
            (DescriptionCase::Lowercase, "Add login", false),
            (DescriptionCase::Uppercase, "Add login", true),
            (DescriptionCase::Uppercase, "add login", false),
            (DescriptionCase::Lowercase, "`cog` command", true),
            (DescriptionCase::Uppercase, "42 is the answer", true),
            (DescriptionCase::Uppercase, "", true),
        ];

        for (case, description, expected) in cases {
            // Act
            let matches = case.matches(description);

            // Assert
            assert_that!(matches).is_equal_to(expected);
        }
    }

    #[test]
    fn description_case_apply_changes_first_letter_only() {
        // Arrange
        let cases = [
            (DescriptionCase::Lowercase, "Add API login", "add API login"),
            (DescriptionCase::Uppercase, "add API login", "Add API login"),
            (DescriptionCase::Uppercase, "élan", "Élan"),
            (DescriptionCase::Lowercase, "", ""),
        ];

        for (case, description, expected) in cases {
            // Act
            let applied = case.apply(description);

            // Assert
            assert_that!(applied.as_str()).is_equal_to(expected);
        }
    }

    #[sealed_test]
    fn should_load_summary_rules_settings() -> anyhow::Result<()> {
        // Arrange
        let settings = r#"
disallow_trailing_whitespace = true
description_case = "uppercase"
"#;
        fs::write("cog.toml", settings)?;

        // Act
        let settings = Settings::try_from(Path::new("."))?;

        // Assert
        assert_that!(settings.disallow_trailing_whitespace).is_true();
        assert_that!(settings.description_case).is_equal_to(Some(DescriptionCase::Uppercase));
        Ok(())
    }

    #[test]
    fn summary_rules_are_disabled_by_default() {
        // Act
        let settings = Settings::default();

        // Assert
        assert_that!(settings.disallow_trailing_whitespace).is_false();
        assert_that!(settings.description_case).is_none();
    }

    #[test]
    fn description_case_is_parsed_case_insensitively() -> anyhow::Result<()> {
        // Act
        let settings = Settings::try_from(r#"description_case = "Uppercase""#.to_string())?;

        // Assert
        assert_that!(settings.description_case).is_equal_to(Some(DescriptionCase::Uppercase));
        Ok(())
    }

    #[test]
    fn invalid_description_case_names_setting_and_values() {
        // Act
        let result = Settings::try_from(r#"description_case = "lowercse""#.to_string());

        // Assert
        let message = result.expect_err("invalid value").to_string();
        assert_that!(message).contains("invalid `description_case` value `lowercse`");
        assert_that!(message).contains("expected `lowercase` or `uppercase`");
    }

    #[sealed_test]
    fn resolve_config_path_defaults_to_root_config() {
        // Act
        let path = resolve_config_path(Path::new("."));

        // Assert
        assert_that!(path).is_equal_to(std::path::PathBuf::from(DEFAULT_CONFIG_PATH));
    }

    #[sealed_test]
    fn resolve_config_path_uses_dot_config_when_only_one() -> anyhow::Result<()> {
        // Arrange
        fs::create_dir(".config")?;
        fs::write(DOT_CONFIG_PATH, "")?;

        // Act
        let path = resolve_config_path(Path::new("."));

        // Assert
        assert_that!(path).is_equal_to(std::path::PathBuf::from(DOT_CONFIG_PATH));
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
        assert_that!(path).is_equal_to(std::path::PathBuf::from(DEFAULT_CONFIG_PATH));
        Ok(())
    }
}

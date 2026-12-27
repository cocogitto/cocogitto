mod commit;
mod mangen;

use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;

use cocogitto::conventional::changelog::context::RemoteContext;
use cocogitto::conventional::changelog::template::{ChangelogSettings, Template};
use cocogitto::conventional::changelog::ReleaseType;
use cocogitto::conventional::commit as conv_commit;
use cocogitto::conventional::version::{IncrementCommand, PreCommand};

use cocogitto::log::filter::{CommitFilter, CommitFilters};
use cocogitto::log::output::Output;
use cocogitto::{check_settings, CocoGitto, CommitHook, SETTINGS};
use cocogitto_settings::{set_config_path, GitHookType};

use crate::commit::prepare_edit_message;
use anyhow::{bail, Context, Result};
use clap::builder::{PossibleValue, PossibleValuesParser};
use clap::{ArgAction, ArgGroup, Args, CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::{shells, Generator};
use clap_complete_nushell::Nushell;
use cocogitto::command::bump::{BumpOptions, PackageBumpOptions};
use cocogitto::command::commit::CommitOptions;

fn hook_profiles() -> PossibleValuesParser {
    let profiles = SETTINGS
        .bump_profiles
        .keys()
        .map(|profile| -> &str { profile });

    profiles.into()
}

fn git_hook_types() -> PossibleValuesParser {
    let hooks = SETTINGS
        .git_hooks
        .keys()
        .map(|hook_type| hook_type.to_string());

    hooks.into()
}

fn packages() -> PossibleValuesParser {
    let profiles = SETTINGS
        .monorepo
        .as_ref()
        .map(|m| m.packages.keys())
        .unwrap_or_default()
        .map(|profile| -> &str { profile });

    profiles.into()
}

/// Shell with auto-generated completion script available.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[non_exhaustive]
pub enum Shell {
    /// Bourne Again SHell (bash)
    Bash,
    /// Elvish shell
    Elvish,
    /// Friendly Interactive SHell (fish)
    Fish,
    /// PowerShell
    PowerShell,
    /// Z SHell (zsh)
    Zsh,
    /// Nu shell (nu)
    Nu,
}

impl Generator for Shell {
    fn file_name(&self, name: &str) -> String {
        match self {
            Shell::Bash => shells::Bash.file_name(name),
            Shell::Elvish => shells::Elvish.file_name(name),
            Shell::Fish => shells::Fish.file_name(name),
            Shell::PowerShell => shells::PowerShell.file_name(name),
            Shell::Zsh => shells::Zsh.file_name(name),
            Shell::Nu => Nushell.file_name(name),
        }
    }

    fn generate(&self, cmd: &clap::Command, buf: &mut dyn std::io::Write) {
        match self {
            Shell::Bash => shells::Bash.generate(cmd, buf),
            Shell::Elvish => shells::Elvish.generate(cmd, buf),
            Shell::Fish => shells::Fish.generate(cmd, buf),
            Shell::PowerShell => shells::PowerShell.generate(cmd, buf),
            Shell::Zsh => shells::Zsh.generate(cmd, buf),
            Shell::Nu => Nushell.generate(cmd, buf),
        }
    }
}

// Hand-rolled so it can work even when `derive` feature is disabled
impl ValueEnum for Shell {
    fn value_variants<'a>() -> &'a [Self] {
        &[
            Shell::Bash,
            Shell::Elvish,
            Shell::Fish,
            Shell::PowerShell,
            Shell::Zsh,
            Shell::Nu,
        ]
    }

    fn to_possible_value<'a>(&self) -> Option<PossibleValue> {
        Some(match self {
            Shell::Bash => PossibleValue::new("bash"),
            Shell::Elvish => PossibleValue::new("elvish"),
            Shell::Fish => PossibleValue::new("fish"),
            Shell::PowerShell => PossibleValue::new("powershell"),
            Shell::Zsh => PossibleValue::new("zsh"),
            Shell::Nu => PossibleValue::new("nu"),
        })
    }
}

/// A command line tool for the conventional commits and semver specifications
#[derive(Parser)]
#[command(
    version,
    name = "cog",
    author = "Paul D. <paul.delafosse@protonmail.com>"
)]
struct Cli {
    /// The level of verbosity: -v for ERROR, -vv for WARNING, -vvv for INFO
    #[arg(long, short = 'v', action = ArgAction::Count)]
    verbose: u8,

    /// Silence all output, no matter the value of verbosity
    #[arg(long, short = 'q')]
    quiet: bool,

    // NOTE: just here to show up in help, not used directly
    /// Path to config file, relative to the repository root
    /// [default: cog.toml, or .config/cog.toml if only that one exists]
    #[arg(long = "config")]
    config: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Verify all commit messages against the conventional commit specification
    Check {
        /// Check commit history, starting from the latest tag to HEAD
        #[arg(short = 'l', long, group = "commit_range")]
        from_latest_tag: bool,

        /// Ignore merge commits messages
        #[arg(short, long)]
        ignore_merge_commits: bool,

        /// Ignore fixup!, squash! and amend! commit messages
        #[arg(long)]
        ignore_fixup_commits: bool,

        /// Check commits in the specified range
        #[arg(group = "commit_range")]
        range: Option<String>,
    },

    /// Create a new conventional commit
    Commit(CommitArgs),

    /// Interactively rename invalid commit messages
    Edit {
        /// Edit non conventional commits, starting from the latest tag to HEAD
        #[arg(short = 'l', long)]
        from_latest_tag: bool,
    },

    /// Like git log but for conventional commits
    Log {
        /// Filter BREAKING CHANGE commits
        #[arg(short = 'B', long)]
        breaking_change: bool,

        /// Filter on commit type
        #[arg(short, long = "type", value_name = "type")]
        typ: Option<Vec<String>>,

        /// Filter on commit author
        #[arg(short, long)]
        author: Option<Vec<String>>,

        /// Filter on commit scope
        #[arg(short, long)]
        scope: Option<Vec<String>>,

        /// Omit error on the commit log
        #[arg(short = 'e', long)]
        no_error: bool,
    },

    /// Verify a single commit message
    #[command(group = ArgGroup::new("verify_input").required(true))]
    Verify {
        /// The commit message
        #[arg(group = "verify_input")]
        message: Option<String>,

        /// Read message from the specified file (use '-' to read from stdin)
        #[arg(short, long, group = "verify_input")]
        file: Option<String>,

        /// Ignore merge commit messages
        #[arg(short, long)]
        ignore_merge_commits: bool,

        /// Ignore fixup!, squash! and amend! commit messages
        #[arg(long)]
        ignore_fixup_commits: bool,
    },

    /// Display a changelog for the given commit oid range
    Changelog {
        /// Generate the changelog in the given spec range
        #[arg(conflicts_with = "at")]
        pattern: Option<String>,

        /// Generate the changelog for a specific git tag
        #[arg(short, long)]
        at: Option<String>,

        /// Generate the changelog with the given template.
        ///
        /// Possible values are 'remote', 'full_hash', 'default' or the path to your template.
        /// If not specified cog will use cog.toml template config or fallback to 'default'.
        #[arg(long, short)]
        template: Option<String>,

        /// Url to use during template generation
        #[arg(long, short, requires_all = ["owner", "repository"])]
        remote: Option<String>,

        /// Repository owner to use during template generation
        #[arg(long, short, requires_all = ["remote", "repository"])]
        owner: Option<String>,

        /// Name of the repository used during template generation
        #[arg(long, requires_all = ["owner", "remote"])]
        repository: Option<String>,

        /// Combine package and global changes into one changelog
        #[arg(short, long)]
        unified: bool,
    },

    /// Get current version
    GetVersion {
        /// Fallback version. Has to be semver compliant.
        #[arg(short, long)]
        fallback: Option<String>,

        /// Specify which package to get the version for in a monorepo.
        #[arg(long, value_parser = packages())]
        package: Option<String>,

        /// Include prerelease versions
        #[arg(short, long)]
        include_prereleases: bool,

        /// Print full tag
        #[arg(short, long)]
        tag: bool,
    },

    /// Commit changelog from latest tag to HEAD and create new tag
    #[command(group = ArgGroup::new("bump-spec").required(true))]
    Bump {
        /// Manually set the target version
        #[arg(long, group = "bump-spec")]
        version: Option<String>,

        /// Automatically suggest the target version
        #[arg(short, long, group = "bump-spec")]
        auto: bool,

        /// Increment the major version
        #[arg(short = 'M', long, group = "bump-spec")]
        major: bool,

        /// Increment the minor version
        #[arg(short, long, group = "bump-spec")]
        minor: bool,

        /// Increment the patch version
        #[arg(short, long, group = "bump-spec")]
        patch: bool,

        /// Set the pre-release version (e.g. "beta.1")
        ///
        /// Or increment based on a pattern (e.g. "beta.*")
        ///
        /// If no value provided, falls back to the pre defined in cog.toml
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        pre: Option<String>,

        /// Set the build suffix
        #[arg(long)]
        build: Option<String>,

        /// Specify the bump profile hooks to run
        #[arg(short = 'H', long, value_parser = hook_profiles())]
        hook_profile: Option<String>,

        /// Specify which package to bump for monorepo
        #[arg(long, value_parser = packages())]
        package: Option<String>,

        /// Annotate tag with given message
        #[arg(short = 'A', long)]
        annotated: Option<String>,

        /// Dry-run: print the target version. No action taken
        #[arg(short, long)]
        dry_run: bool,

        /// Add the skip-ci string defined in the cog.toml (or defaults to [skip ci]) to the bump commit
        #[arg(long = "skip-ci")]
        skip_ci: bool,

        /// Override and add the skip-ci string with the provided value to the bump commit
        #[arg(long = "skip-ci-override")]
        skip_ci_override: Option<String>,

        /// Don't fail if there are untracked or uncommitted files
        #[arg(long = "skip-untracked")]
        skip_untracked: bool,

        /// Disable the creation of the bump commit
        #[arg(long = "disable-bump-commit")]
        disable_bump_commit: bool,

        /// Disable changelog generation, as `disable_changelog = true` in cog.toml does
        #[arg(long = "disable-changelog")]
        disable_changelog: bool,

        /// Also bump packages on manual bump
        ///
        /// Overrides the default behaviour for --patch, --minor, --major and --version to only
        /// bump the global version for monorepos. Useful to bump to version 1.0.0.
        #[arg(long, conflicts_with = "auto")]
        include_packages: bool,
    },

    /// Install cog config files
    Init {
        /// Path to initialized dir
        #[arg(default_value = ".")]
        path: PathBuf,
    },

    /// Add git hooks to the repository
    InstallHook {
        /// Type of hook to install
        #[arg(value_parser = git_hook_types(),  group = "git-hooks")]
        hook_type: Vec<String>,
        /// Install all git-hooks
        #[arg(short, long, group = "git-hooks")]
        all: bool,
        /// Overwrite existing git-hooks
        #[arg(short, long)]
        overwrite: bool,
    },

    /// Generate shell completions
    GenerateCompletions {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: Shell,
    },

    /// Generate manpage
    #[command(hide = true)]
    GenerateManpages { output_dir: PathBuf },
}

#[derive(Args)]
struct CommitArgs {
    /// Conventional commit type
    #[arg(name = "type", value_name = "TYPE", value_parser = commit::commit_types())]
    typ: String,

    /// Commit description
    message: String,

    /// Conventional commit scope
    scope: Option<String>,

    /// Create a BREAKING CHANGE commit
    #[arg(short = 'B', long)]
    breaking_change: bool,

    /// Open commit message in an editor
    #[arg(short, long)]
    edit: bool,

    /// Sign this commit
    #[arg(short, long)]
    sign: bool,

    /// Add the skip-ci string defined in the cog.toml (or defaults to [skip ci]) to the commit
    #[arg(long = "skip-ci")]
    skip_ci: bool,

    /// Override and add the <SKIP_CI_OVERRIDE> string to the commit
    #[arg(long = "skip-ci-override")]
    skip_ci_override: Option<String>,

    /// Add files to the commit (similar to git add .)
    #[arg(short, long = "add")]
    add_files: bool,

    /// Update but doesn't add files to the commit (similar to git add -u .)
    #[arg(short, long = "update")]
    update_files: bool,
}

/// Reads the `--config` value and the subcommand name from the raw arguments, before the full CLI
/// is built: the full CLI needs the config to list the possible commit types.
/// `--config` is the only global option taking a value, so the other arguments starting with `-`
/// are flags, in any order, and the first remaining argument is the subcommand.
fn bootstrap_args(args: impl IntoIterator<Item = String>) -> (Option<String>, Option<String>) {
    let mut config_path = None;
    let mut args = args.into_iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        } else if arg == "--config" {
            config_path = args.next();
        } else if let Some(value) = arg.strip_prefix("--config=") {
            config_path = Some(value.to_string());
        } else if !arg.starts_with('-') {
            return (config_path, Some(arg));
        }
    }
    (config_path, None)
}

fn main() -> Result<()> {
    let args = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned());
    let (config_path, subcommand) = bootstrap_args(args);
    if let Some(config_path) = config_path {
        set_config_path(config_path);
    }

    // Fail early rather than silently falling back to the default settings.
    // `cog init` creates the config, so it must not be blocked by a broken one.
    if subcommand.as_deref() != Some("init") {
        check_settings()?;
    }

    let cli = Cli::parse();

    init_logs(cli.verbose, cli.quiet);

    match cli.command {
        Command::GetVersion {
            fallback,
            package,
            include_prereleases,
            tag,
        } => {
            let cocogitto = CocoGitto::get()?;
            cocogitto.get_latest_version(fallback, package, include_prereleases, tag)?
        }
        Command::Bump {
            version,
            auto,
            major,
            minor,
            patch,
            pre,
            build,
            hook_profile,
            package,
            annotated,
            dry_run,
            skip_ci,
            skip_ci_override,
            skip_untracked,
            disable_bump_commit,
            disable_changelog,
            include_packages,
        } => {
            let mut cocogitto = CocoGitto::get()?;
            let is_monorepo = SETTINGS
                .monorepo
                .as_ref()
                .map(|m| !m.packages.is_empty())
                .unwrap_or(false);

            let increment = match version {
                Some(version) => IncrementCommand::Manual(version),
                None if auto => match package.as_ref() {
                    Some(package) => {
                        if !is_monorepo {
                            bail!("Cannot create package version on non mono-repository config")
                        };

                        IncrementCommand::AutoPackage(package.to_owned())
                    }
                    None => IncrementCommand::Auto,
                },
                None if major => IncrementCommand::Major,
                None if minor => IncrementCommand::Minor,
                None if patch => IncrementCommand::Patch,
                _ => unreachable!(),
            };

            let pre_release = pre.as_deref().map(|pre| {
                if pre.is_empty() {
                    PreCommand::Auto(&SETTINGS.pre)
                } else if pre.contains('*') {
                    PreCommand::Auto(pre)
                } else {
                    PreCommand::Exact(pre)
                }
            });

            if is_monorepo {
                match package {
                    Some(package_name) => {
                        // Safe unwrap here, package name is validated by clap
                        let package = SETTINGS
                            .monorepo
                            .as_ref()
                            .and_then(|m| m.packages.get(&package_name))
                            .unwrap();

                        let opts = PackageBumpOptions {
                            package_name: &package_name,
                            package,
                            increment,
                            pre_release,
                            build: build.as_deref(),
                            hooks_config: hook_profile.as_deref(),
                            annotated,
                            dry_run,
                            skip_ci,
                            skip_ci_override,
                            skip_untracked,
                            disable_bump_commit,
                            disable_changelog,
                        };

                        cocogitto.create_package_version(opts)?
                    }
                    None => {
                        let opts = BumpOptions {
                            increment,
                            pre_release,
                            build: build.as_deref(),
                            hooks_config: hook_profile.as_deref(),
                            annotated,
                            dry_run,
                            skip_ci,
                            skip_ci_override,
                            skip_untracked,
                            disable_bump_commit,
                            disable_changelog,
                            include_packages,
                        };

                        cocogitto.create_monorepo_version(opts)?
                    }
                }
            } else {
                let opts = BumpOptions {
                    increment,
                    pre_release,
                    build: build.as_deref(),
                    hooks_config: hook_profile.as_deref(),
                    annotated,
                    dry_run,
                    skip_ci,
                    skip_ci_override,
                    skip_untracked,
                    disable_bump_commit,
                    disable_changelog,
                    include_packages,
                };
                cocogitto.create_version(opts)?
            }
        }
        Command::Verify {
            message,
            file,
            ignore_merge_commits,
            ignore_fixup_commits,
        } => {
            let ignore_merge_commits = ignore_merge_commits || SETTINGS.ignore_merge_commits;
            let ignore_fixup_commits = ignore_fixup_commits || SETTINGS.ignore_fixup_commits;
            let author = CocoGitto::get()
                .ok()
                .and_then(|cogito| cogito.get_committer().ok());

            let commit_message = match (message, file) {
                (Some(message), None) => message,
                (None, Some(file_path)) => {
                    if file_path == "-" {
                        // Read from stdin
                        let mut buffer = String::new();
                        io::stdin()
                            .read_to_string(&mut buffer)
                            .context("Could not read from stdin")?;
                        buffer
                    } else {
                        let path = PathBuf::from(&file_path);
                        if !path.exists() {
                            bail!("File {file_path:#?} does not exist");
                        }

                        match fs::read_to_string(&path) {
                            Err(e) => bail!("Could not read the file ({e})"),
                            Ok(msg) => msg,
                        }
                    }
                }
                (None, None) => unreachable!(),
                (Some(_), Some(_)) => unreachable!(),
            };

            conv_commit::verify(
                author,
                &commit_message,
                ignore_merge_commits,
                ignore_fixup_commits,
            )?;
        }
        Command::Check {
            from_latest_tag,
            ignore_merge_commits,
            ignore_fixup_commits,
            range,
        } => {
            let cocogitto = CocoGitto::get()?;
            let from_latest_tag = from_latest_tag || SETTINGS.from_latest_tag;
            let ignore_merge_commits = ignore_merge_commits || SETTINGS.ignore_merge_commits;
            let ignore_fixup_commits = ignore_fixup_commits || SETTINGS.ignore_fixup_commits;
            cocogitto.check(
                from_latest_tag,
                ignore_merge_commits,
                ignore_fixup_commits,
                range,
            )?;
        }
        Command::Edit { from_latest_tag } => {
            let cocogitto = CocoGitto::get()?;
            let from_latest_tag = from_latest_tag || SETTINGS.from_latest_tag;
            cocogitto.check_and_edit(from_latest_tag)?;
        }
        Command::Log {
            breaking_change,
            typ,
            author,
            scope,
            no_error,
        } => {
            let cocogitto = CocoGitto::get()?;

            let repo_tag_name = cocogitto.get_repo_tag_name();
            let repo_tag_name = repo_tag_name.as_deref().unwrap_or("cog log");

            let mut output = Output::builder()
                .with_pager_from_env("PAGER")
                .with_file_name(repo_tag_name)
                .build()?;

            let mut filters = vec![];
            if let Some(commit_types) = typ {
                filters.extend(
                    commit_types
                        .iter()
                        .map(|commit_type| CommitFilter::Type(commit_type.as_str().into())),
                );
            }

            if let Some(scopes) = scope {
                filters.extend(scopes.into_iter().map(CommitFilter::Scope));
            }

            if let Some(authors) = author {
                filters.extend(authors.into_iter().map(CommitFilter::Author));
            }

            if breaking_change {
                filters.push(CommitFilter::BreakingChange);
            }

            if no_error {
                filters.push(CommitFilter::NoError);
            }

            let filters = CommitFilters(filters);

            let content = cocogitto.get_log(filters)?;
            match output.handle()?.write_all(content.as_bytes()) {
                // The pager was closed before reading the whole log (e.g. by pressing `q`)
                Err(err) if err.kind() == io::ErrorKind::BrokenPipe => {}
                result => result.context("failed to write log into the pager")?,
            }
        }
        Command::Changelog {
            pattern,
            at,
            template,
            remote,
            owner,
            repository,
            unified,
        } => {
            let cocogitto = CocoGitto::get()?;

            let context = RemoteContext::try_new(remote, repository, owner)
                .or_else(|| SETTINGS.get_template_context());
            let template = template.as_ref().or(SETTINGS.changelog.template.as_ref());
            let template = if let Some(template) = template {
                Template::from_arg(template, context, unified)?
            } else {
                Template::fallback(unified)
            };

            // TODO: fallback to tag here
            let pattern = pattern.as_deref().unwrap_or("..");
            let result = match at {
                Some(at) => cocogitto.get_changelog_at_tag(&at, template)?,
                None => {
                    if SETTINGS
                        .monorepo
                        .as_ref()
                        .map(|m| !m.packages.is_empty())
                        .unwrap_or(false)
                    {
                        cocogitto.get_monorepo_changelog(pattern, template, unified)?
                    } else {
                        let changelog = cocogitto.get_changelog(pattern, true)?;
                        changelog.into_markdown(template, ReleaseType::Standard)?
                    }
                }
            };
            println!("{result}");
        }
        Command::Init { path } => {
            cocogitto::command::init::init(&path)?;
        }
        Command::InstallHook {
            hook_type: hook_types,
            all,
            overwrite,
        } => {
            let cocogitto = CocoGitto::get()?;
            if all {
                cocogitto.install_all_hooks(overwrite)?;
                return Ok(());
            };

            let hook_types = hook_types.into_iter().map(GitHookType::from).collect();

            cocogitto.install_git_hooks(overwrite, hook_types)?;
        }
        Command::GenerateCompletions { shell } => {
            clap_complete::generate(shell, &mut Cli::command(), "cog", &mut std::io::stdout());
        }
        Command::GenerateManpages { output_dir } => {
            mangen::generate_manpages(&output_dir)?;
        }
        Command::Commit(CommitArgs {
            typ,
            message,
            scope,
            breaking_change,
            edit,
            sign,
            skip_ci,
            skip_ci_override,
            add_files,
            update_files,
        }) => {
            let cocogitto = CocoGitto::get()?;
            cocogitto.run_commit_hook(CommitHook::PreCommit)?;
            let commit_message_path = cocogitto.prepare_edit_message_path();

            let commit_message = if skip_ci || skip_ci_override.is_some() {
                format!(
                    "{} {}",
                    message,
                    skip_ci_override.unwrap_or(SETTINGS.skip_ci.clone())
                )
            } else {
                message
            };

            let template = prepare_edit_message(
                &typ,
                &commit_message,
                scope.as_deref(),
                breaking_change,
                &commit_message_path,
            )?;
            cocogitto.run_commit_hook(CommitHook::PrepareCommitMessage(template))?;

            let (body, footer, breaking) = if edit {
                commit::edit_message(&commit_message_path, breaking_change)?
            } else {
                (None, None, breaking_change)
            };

            let opts = CommitOptions {
                commit_type: &typ,
                scope,
                summary: commit_message,
                body,
                footer,
                breaking,
                sign,
                add_files,
                update_files,
            };

            cocogitto.conventional_commit(opts)?;
            cocogitto.run_commit_hook(CommitHook::PostCommit)?;
        }
    }

    println!();
    Ok(())
}

fn init_logs(verbose: u8, quiet: bool) {
    let verbosity = if verbose == 0 { 2 } else { verbose - 1 };
    stderrlog::new()
        .module(module_path!())
        .modules(vec!["cocogitto"])
        .quiet(quiet)
        .verbosity(verbosity as usize)
        .show_level(false)
        .show_module_names(false)
        .init()
        .unwrap();
}

#[cfg(test)]
mod test {
    use super::bootstrap_args;
    use speculoos::prelude::*;

    fn bootstrap(args: &[&str]) -> (Option<String>, Option<String>) {
        bootstrap_args(
            std::iter::once("cog")
                .chain(args.iter().copied())
                .map(str::to_string),
        )
    }

    #[test]
    fn bootstrap_reads_config_after_flags() {
        // Act
        let parsed = bootstrap(&["-q", "-vv", "--config", "custom.toml", "verify", "msg"]);

        // Assert
        assert_that!(parsed)
            .is_equal_to((Some("custom.toml".to_string()), Some("verify".to_string())));
    }

    #[test]
    fn bootstrap_reads_config_with_equals_sign() {
        // Act
        let parsed = bootstrap(&["--config=custom.toml", "-q", "check"]);

        // Assert
        assert_that!(parsed)
            .is_equal_to((Some("custom.toml".to_string()), Some("check".to_string())));
    }

    #[test]
    fn bootstrap_ignores_config_after_subcommand() {
        // Act
        let parsed = bootstrap(&["verify", "--config", "custom.toml"]);

        // Assert
        assert_that!(parsed).is_equal_to((None, Some("verify".to_string())));
    }

    #[test]
    fn bootstrap_without_subcommand() {
        // Act
        let parsed = bootstrap(&["--version"]);

        // Assert
        assert_that!(parsed).is_equal_to((None, None));
    }

    #[test]
    fn bootstrap_stops_at_double_dash() {
        // Act
        let parsed = bootstrap(&["-v", "--", "--config", "custom.toml"]);

        // Assert
        assert_that!(parsed).is_equal_to((None, None));
    }
}

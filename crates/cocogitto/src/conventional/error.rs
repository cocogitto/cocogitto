use crate::conventional::commit::NOT_COMMITTED;
use cocogitto_core::{TagError, SETTINGS};

use crate::git::error::Git2Error;
use crate::COMMITS_METADATA;
use cocogitto_settings::DescriptionCase;
use colored::Colorize;
use conventional_commit_parser::error::{ParseError, ParseErrorKind};
use itertools::Itertools;
use pest::error::LineColLocation;
use serde::de::StdError;
use std::fmt;
use std::fmt::{Display, Formatter};

#[derive(Debug, Clone)]
pub enum ConventionalCommitError {
    CommitFormat {
        oid: String,
        summary: String,
        author: String,
        cause: ParseError,
    },
    CommitTypeNotAllowed {
        oid: String,
        summary: String,
        commit_type: String,
        author: String,
    },
    CommitScopeNotDefined {
        oid: String,
        summary: String,
        scope: String,
        author: String,
    },
    TrailingWhitespace {
        oid: String,
        summary: String,
        author: String,
    },
    DescriptionCase {
        oid: String,
        summary: String,
        author: String,
        case: DescriptionCase,
        suggestion: String,
    },
    ParseError(ParseError),
}

#[derive(Debug)]
pub enum BumpError {
    Git2Error(Git2Error),
    TagError(TagError),
    SemVerError(semver::Error),
    FmtError(fmt::Error),
    NoCommitFound,
}

impl Display for BumpError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "failed to bump version\n")?;
        match self {
            BumpError::Git2Error(err) => writeln!(f, "\t{err}"),
            BumpError::TagError(err) => writeln!(f, "\t{err}"),
            BumpError::SemVerError(err) => writeln!(f, "\t{err}"),
            BumpError::FmtError(err) => writeln!(f, "\t{err}"),
            BumpError::NoCommitFound => writeln!(
                f,
                r#"cause: No conventional commit found to bump current version.
    Only feature, bug fix and breaking change commits will trigger an automatic bump.

suggestion: Please see https://conventionalcommits.org/en/v1.0.0/#summary for more information.
    Alternatively consider using `cog bump <--version <VERSION>|--auto|--major|--minor>`
"#
            ),
        }
    }
}

impl From<Git2Error> for BumpError {
    fn from(err: Git2Error) -> Self {
        Self::Git2Error(err)
    }
}

impl From<TagError> for BumpError {
    fn from(err: TagError) -> Self {
        Self::TagError(err)
    }
}

impl From<semver::Error> for BumpError {
    fn from(err: semver::Error) -> Self {
        Self::SemVerError(err)
    }
}

impl From<fmt::Error> for BumpError {
    fn from(err: fmt::Error) -> Self {
        Self::FmtError(err)
    }
}

const EXPECTED_FORMAT: &str = "<type>[(<scope>)][!]: <description>";
const EXPECTED_FOOTER_FORMAT: &str = "<token>: <value> or <token> #<value>";

impl Display for ConventionalCommitError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ConventionalCommitError::CommitFormat {
                summary,
                oid,
                author,
                cause,
            } => {
                write_header(f, oid, author, summary)?;
                write_parse_error(f, cause, "\t")
            }
            ConventionalCommitError::CommitTypeNotAllowed {
                summary,
                commit_type,
                oid,
                author,
            } => {
                write_header(f, oid, author, summary)?;
                writeln!(
                    f,
                    "\t{}Commit type `{}` not allowed",
                    "Error: ".yellow().bold(),
                    commit_type.red()
                )?;
                let hints = commit_type_hints(commit_type, &allowed_commit_types());
                write_hints(f, &hints, "\t")
            }
            ConventionalCommitError::CommitScopeNotDefined {
                oid,
                summary,
                scope,
                author,
            } => {
                write_header(f, oid, author, summary)?;
                writeln!(
                    f,
                    "\t{}Commit scope `{}` not allowed",
                    "Error: ".yellow().bold(),
                    scope.red()
                )?;
                let hints = scope_hints(SETTINGS.commit_scopes().as_deref());
                write_hints(f, &hints, "\t")
            }
            ConventionalCommitError::TrailingWhitespace {
                oid,
                summary,
                author,
            } => {
                write_header(f, oid, author, summary)?;
                writeln!(
                    f,
                    "\t{}Commit summary ends with trailing whitespace",
                    "Error: ".yellow().bold(),
                )?;
                let hints = trailing_whitespace_hints(summary);
                write_hints(f, &hints, "\t")
            }
            ConventionalCommitError::DescriptionCase {
                oid,
                summary,
                author,
                case,
                suggestion,
            } => {
                write_header(f, oid, author, summary)?;
                writeln!(
                    f,
                    "\t{}Commit description must start with {} letter",
                    "Error: ".yellow().bold(),
                    case_article(*case),
                )?;
                let hints = description_case_hints(suggestion);
                write_hints(f, &hints, "\t")
            }
            ConventionalCommitError::ParseError(err) => {
                writeln!(f, "{}", "Invalid commit message".bold().red())?;
                write_parse_error(f, err, "\t")
            }
        }
    }
}

fn write_header(f: &mut Formatter<'_>, oid: &str, author: &str, summary: &str) -> fmt::Result {
    if oid == NOT_COMMITTED {
        writeln!(f, "{}", "Invalid commit message".bold().red())?;
    } else {
        writeln!(
            f,
            "{}{} {}",
            "Errored commit: ".bold().red(),
            oid,
            format!("<{author}>").blue()
        )?;
    }

    writeln!(
        f,
        "\t{}'{}'",
        "Commit message: ".yellow().bold(),
        summary.italic()
    )
}

fn write_parse_error(f: &mut Formatter<'_>, cause: &ParseError, indent: &str) -> fmt::Result {
    writeln!(
        f,
        "{indent}{}{}",
        "Error: ".yellow().bold(),
        cause.kind.as_ref()
    )?;

    let line_text = cause.inner.line().trim_end();
    let (line, col) = match cause.inner.line_col {
        LineColLocation::Pos(pos) => pos,
        LineColLocation::Span(start, _) => start,
    };
    let gutter = " ".repeat(line.to_string().len());
    writeln!(f)?;
    writeln!(f, "{indent}{} {line_text}", format!("{line} |").blue())?;
    writeln!(
        f,
        "{indent}{} {}{}",
        format!("{gutter} |").blue(),
        " ".repeat(col.saturating_sub(1)),
        "^".red().bold()
    )?;
    writeln!(f)?;

    let scopes = SETTINGS.commit_scopes();
    let hints = parse_error_hints(
        &cause.kind,
        line_text,
        &allowed_commit_types(),
        scopes.as_deref(),
    );
    write_hints(f, &hints, indent)
}

fn write_hints(f: &mut Formatter<'_>, hints: &[String], indent: &str) -> fmt::Result {
    for hint in hints {
        writeln!(f, "{indent}{hint}")?;
    }
    Ok(())
}

fn allowed_commit_types() -> Vec<String> {
    COMMITS_METADATA
        .keys()
        .map(|commit_type| commit_type.as_ref().to_string())
        .sorted()
        .collect()
}

fn parse_error_hints(
    kind: &ParseErrorKind,
    line: &str,
    allowed_types: &[String],
    allowed_scopes: Option<&[String]>,
) -> Vec<String> {
    let mut hints = vec![];
    match kind {
        ParseErrorKind::MalformedOrUnexpectedFooterSeparator => {
            hints.push(format!("Expected footer format: {EXPECTED_FOOTER_FORMAT}"));
            hints.push(
                "Footers must be separated from the body by a blank line, e.g. `Refs: #123`"
                    .to_string(),
            );
            return hints;
        }
        ParseErrorKind::MissingSeparator => {
            hints.push(format!("Expected format: {EXPECTED_FORMAT}"));
            if let Some(fixed) = suggest_missing_separator(line, allowed_types) {
                hints.push(format!("Did you mean `{fixed}`?"));
            }
            hints.push(allowed_types_hint(allowed_types));
        }
        ParseErrorKind::MissingWhiteSpace => {
            hints.push(format!("Expected format: {EXPECTED_FORMAT}"));
            if let Some(fixed) = suggest_missing_whitespace(line) {
                hints.push(format!("Did you mean `{fixed}`?"));
            }
        }
        ParseErrorKind::UnexpectedParenthesis
        | ParseErrorKind::UnexpectedWhitespaceOrNewLine
        | ParseErrorKind::MalformedScope => {
            hints.push(format!("Expected format: {EXPECTED_FORMAT}"));
            hints.push(
                "A scope goes in parentheses right after the type, with no whitespace \
                or nested parentheses, e.g. `feat(api): add pagination`"
                    .to_string(),
            );
            hints.extend(scope_hints(allowed_scopes));
        }
        ParseErrorKind::Other => {
            hints.push(format!("Expected format: {EXPECTED_FORMAT}"));
            hints.push(allowed_types_hint(allowed_types));
        }
    }
    hints
}

fn allowed_types_hint(allowed_types: &[String]) -> String {
    format!("Allowed types: {}", allowed_types.join(", "))
}

fn commit_type_hints(commit_type: &str, allowed_types: &[String]) -> Vec<String> {
    let mut hints = vec![allowed_types_hint(allowed_types)];
    if let Some(closest) = closest_match(commit_type, allowed_types) {
        hints.push(format!("Did you mean `{closest}`?"));
    }
    hints.push(format!(
        "To allow `{commit_type}`, declare it under [commit_types] in cog.toml"
    ));
    hints
}

fn trailing_whitespace_hints(summary: &str) -> Vec<String> {
    vec![
        format!("Did you mean `{}`?", summary.trim_end()),
        "Trailing whitespace is disallowed by `disallow_trailing_whitespace` in cog.toml"
            .to_string(),
    ]
}

fn case_article(case: DescriptionCase) -> String {
    match case {
        DescriptionCase::Lowercase => "a lowercase".to_string(),
        DescriptionCase::Uppercase => "an uppercase".to_string(),
    }
}

fn description_case_hints(suggestion: &str) -> Vec<String> {
    vec![
        format!("Did you mean `{suggestion}`?"),
        "The description case is set by `description_case` in cog.toml".to_string(),
    ]
}

fn scope_hints(allowed_scopes: Option<&[String]>) -> Vec<String> {
    match allowed_scopes {
        Some([]) => vec!["No scopes are allowed: `scopes` is empty in cog.toml".to_string()],
        Some(scopes) => vec![
            format!("Allowed scopes: {}", scopes.join(", ")),
            "Allowed scopes are defined by `scopes` in cog.toml".to_string(),
        ],
        None => vec![],
    }
}

/// `fix the login page` -> `fix: the login page`, when the first word is an allowed type.
fn suggest_missing_separator(line: &str, allowed_types: &[String]) -> Option<String> {
    let (first_word, rest) = line.split_once(' ')?;
    let rest = rest.trim_start();
    if rest.is_empty() || rest.starts_with('(') || rest.contains(':') {
        return None;
    }

    let commit_type = closest_match(first_word.trim_end_matches(['.', ',', ';']), allowed_types)?;
    Some(format!("{commit_type}: {rest}"))
}

/// `feat:add login` -> `feat: add login`.
fn suggest_missing_whitespace(line: &str) -> Option<String> {
    let (head, tail) = line.split_once(':')?;
    if tail.is_empty() || tail.starts_with(' ') {
        return None;
    }
    Some(format!("{head}: {tail}"))
}

/// Find the allowed value closest to `input`: a case-insensitive match, a prefix
/// (`feature` -> `feat`) or a value within a small edit distance (`chroe` -> `chore`).
pub(crate) fn closest_match<'a>(input: &str, candidates: &'a [String]) -> Option<&'a str> {
    let input = input.to_lowercase();
    if input.is_empty() {
        return None;
    }

    if let Some(exact) = candidates.iter().find(|c| c.to_lowercase() == input) {
        return Some(exact);
    }

    let prefix_match = candidates
        .iter()
        .filter(|c| c.len() >= 2 && input.len() >= 2)
        .filter(|c| {
            let c = c.to_lowercase();
            input.starts_with(&c) || c.starts_with(&input)
        })
        .max_by_key(|c| c.len());

    if let Some(candidate) = prefix_match {
        return Some(candidate);
    }

    let max_distance = if input.len() <= 3 { 1 } else { 2 };
    candidates
        .iter()
        .map(|c| (levenshtein(&input, &c.to_lowercase()), c))
        .filter(|(distance, _)| *distance <= max_distance)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, c)| c.as_str())
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current[j + 1] = substitution.min(previous[j + 1] + 1).min(current[j] + 1);
        }
        previous = current;
    }
    previous[b.len()]
}

impl StdError for ConventionalCommitError {}
impl StdError for BumpError {}

#[cfg(test)]
mod test {
    use super::*;
    use speculoos::prelude::*;

    fn types() -> Vec<String> {
        ["chore", "docs", "feat", "fix", "refactor"]
            .iter()
            .map(|t| t.to_string())
            .collect()
    }

    #[test]
    fn closest_match_finds_case_insensitive_match() {
        // Arrange
        let types = types();

        // Act
        let closest = closest_match("FIX", &types);

        // Assert
        assert_that!(closest).is_equal_to(Some("fix"));
    }

    #[test]
    fn closest_match_finds_prefix() {
        // Arrange
        let types = types();

        // Act
        let closest = closest_match("feature", &types);

        // Assert
        assert_that!(closest).is_equal_to(Some("feat"));
    }

    #[test]
    fn closest_match_finds_typo() {
        // Arrange
        let types = types();

        // Act
        let closest = closest_match("chroe", &types);

        // Assert
        assert_that!(closest).is_equal_to(Some("chore"));
    }

    #[test]
    fn closest_match_returns_none_when_nothing_is_close() {
        // Arrange
        let types = types();

        // Act
        let closest = closest_match("bad", &types);

        // Assert
        assert_that!(closest).is_none();
    }

    #[test]
    fn levenshtein_computes_edit_distance() {
        // Arrange
        let cases = [("", "abc", 3), ("kitten", "sitting", 3), ("fix", "fix", 0)];

        for (a, b, expected) in cases {
            // Act
            let distance = levenshtein(a, b);

            // Assert
            assert_that!(distance).is_equal_to(expected);
        }
    }

    #[test]
    fn suggest_missing_separator_ignores_unknown_type() {
        // Arrange
        let types = types();

        // Act
        let suggestion = suggest_missing_separator("bad commit message", &types);

        // Assert
        assert_that!(suggestion).is_none();
    }

    #[test]
    fn suggest_missing_separator_ignores_scope_with_space() {
        // Arrange
        let types = types();

        // Act
        let suggestion = suggest_missing_separator("feat (api): add login", &types);

        // Assert
        assert_that!(suggestion).is_none();
    }

    #[test]
    fn suggest_missing_whitespace_inserts_space() {
        // Act
        let suggestion = suggest_missing_whitespace("feat(api):add login");

        // Assert
        assert_that!(suggestion).is_equal_to(Some("feat(api): add login".to_string()));
    }

    #[test]
    fn scope_hints_without_scopes_setting_is_empty() {
        // Act
        let hints = scope_hints(None);

        // Assert
        assert_that!(hints).is_empty();
    }

    #[test]
    fn footer_hints_do_not_list_types() {
        // Arrange
        let types = types();

        // Act
        let hints = parse_error_hints(
            &ParseErrorKind::MalformedOrUnexpectedFooterSeparator,
            "Refs 123",
            &types,
            None,
        );

        // Assert
        assert_that!(hints.join("\n")).contains(EXPECTED_FOOTER_FORMAT);
        assert_that!(hints.join("\n")).does_not_contain("Allowed types");
    }

    #[test]
    fn missing_whitespace_hints_suggest_fix() {
        // Arrange
        let types = types();

        // Act
        let hints = parse_error_hints(
            &ParseErrorKind::MissingWhiteSpace,
            "feat:add login",
            &types,
            None,
        );

        // Assert
        assert_that!(hints).contains(format!("Expected format: {EXPECTED_FORMAT}"));
        assert_that!(hints).contains("Did you mean `feat: add login`?".to_string());
    }

    #[test]
    fn malformed_scope_hints_list_allowed_scopes() {
        // Arrange
        let types = types();
        let scopes = vec!["api".to_string(), "cli".to_string()];

        // Act
        let hints = parse_error_hints(
            &ParseErrorKind::UnexpectedWhitespaceOrNewLine,
            "feat(my scope): add login",
            &types,
            Some(&scopes),
        );

        // Assert
        assert_that!(hints.join("\n")).contains("A scope goes in parentheses");
        assert_that!(hints).contains("Allowed scopes: api, cli".to_string());
        assert_that!(hints.join("\n")).does_not_contain("Allowed types");
    }

    #[test]
    fn other_parse_error_hints_list_allowed_types() {
        // Arrange
        let types = types();

        // Act
        let hints = parse_error_hints(&ParseErrorKind::Other, "", &types, None);

        // Assert
        assert_that!(hints).contains(format!("Expected format: {EXPECTED_FORMAT}"));
        assert_that!(hints).contains("Allowed types: chore, docs, feat, fix, refactor".to_string());
    }

    #[test]
    fn suggest_missing_whitespace_ignores_line_with_space() {
        // Act
        let suggestion = suggest_missing_whitespace("feat: add login");

        // Assert
        assert_that!(suggestion).is_none();
    }

    #[test]
    fn closest_match_ignores_empty_input() {
        // Arrange
        let types = types();

        // Act
        let closest = closest_match("", &types);

        // Assert
        assert_that!(closest).is_none();
    }

    #[test]
    fn trailing_whitespace_hints_suggest_trimmed_summary() {
        // Act
        let hints = trailing_whitespace_hints("feat: add login \t");

        // Assert
        assert_that!(hints).contains("Did you mean `feat: add login`?".to_string());
        assert_that!(hints.join("\n")).contains("disallow_trailing_whitespace");
    }

    #[test]
    fn description_case_error_names_expected_case() {
        // Arrange
        let error = ConventionalCommitError::DescriptionCase {
            oid: "abc123".to_string(),
            summary: "feat: add login".to_string(),
            author: "Tom".to_string(),
            case: DescriptionCase::Uppercase,
            suggestion: "feat: Add login".to_string(),
        };

        // Act
        let message = error.to_string();

        // Assert
        assert_that!(message).contains("Errored commit: abc123 <Tom>");
        assert_that!(message).contains("must start with an uppercase letter");
        assert_that!(message).contains("Did you mean `feat: Add login`?");
        assert_that!(message).contains("description_case");
    }

    #[test]
    fn trailing_whitespace_error_shows_summary_with_whitespace() {
        // Arrange
        let error = ConventionalCommitError::TrailingWhitespace {
            oid: NOT_COMMITTED.to_string(),
            summary: "feat: add login ".to_string(),
            author: "Tom".to_string(),
        };

        // Act
        let message = error.to_string();

        // Assert
        assert_that!(message).contains("Invalid commit message");
        assert_that!(message).contains("'feat: add login '");
        assert_that!(message).contains("Commit summary ends with trailing whitespace");
    }
}
